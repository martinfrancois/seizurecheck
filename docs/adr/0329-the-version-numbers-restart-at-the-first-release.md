---
status: accepted
date: 2026-12-03
decision-makers: ["implementing coding agent, under martinfrancois's autonomy rule of 2026-11-13 and his rule of 2026-12-01 against compatibility before the first release"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# The version numbers restart at the first release

Narrowed by [ADR 0357](0357-breaking-changes-stay-allowed-until-1-0-0.md): from the first release
on, the numbers change when their meaning changes, and until 1.0.0 seizurecheck reads no earlier
format of its own.

## Context and Problem Statement

Three numbers had counted every change since the first commits. The report's `schema_version`
([ADR 0060](0060-json-report-is-a-versioned-contract-with-a-generated-schema.md)) stood at 2.9,
raised a minor step for each added field and a major step once. The analysis version of each rule
set ([ADR 0032](0032-tool-version-and-analysis-version-per-standard.md)) stood at 37 for ITU-R,
Ofcom and ISO, 36 for NHK/JBA, 18 for WCAG and 14 for the Trace proposal. The format of the
release results file (`cargo xtask reference-results`) stood at 2. No release, no tag and no
report outside the repository carries any of them. A first public report that says schema 2.9 and
analysis version 37 would tell a user that 36 earlier analyses existed, none of which the user can
see or compare with. Should the numbers carry on at the first release, or start again?

## Decision Drivers

* A number in a report means something to a user only if a released version stands behind it.
* No compatibility, migration or history logic before the first release
  ([ADR 0318](0318-no-compatibility-with-an-earlier-seizurecheck-before-the-first-release.md)).
* After the first release, ADR 0032 and ADR 0060 apply unchanged.

## Considered Options

* Restart at the first release
* Keep counting from where the numbers stand

## Decision Outcome

Chosen option: "Restart at the first release", because nobody holds a report or a results file
of the earlier numbers, so nothing breaks, and the first published report starts the counters a
user compares against.

This narrows ADR 0032 and ADR 0060, and ADR 0238 for the results format: their counters start at
the first release, with `schema_version` 1.0, analysis version 1 for each of the six rule sets and
release results format 1. Until that release the numbers stay there: a change that alters a
verdict, a result or the report updates the pinned digests, the schema and the recorded results
and keeps the numbers, since no released report or file carries them yet. From the first release
on, every change raises them as those records say. Decision records, research notes and archived changes written before the
restart name analysis and schema versions of that earlier count; they describe what was measured
then and are not version numbers a report can carry. The schema's field descriptions no longer say
in which earlier version a field was added, and the specs no longer list what earlier analysis
versions covered.

The restart itself changes no verdict. The Trace digests that tests pin beside each analysis
version stay the same, and every recorded verdict of the real footage stays the same while its
analysis version and its report digest change.

### Consequences

* Good, because a user's first report starts at 1, and every later number marks a released change.
* Good, because the schema's descriptions and the specs describe one format, not its history.
* Bad, because a reader of an older decision record meets numbers such as "analysis version 10"
  that no report will carry. This record is where they are explained.
* Bad, because until the first release a verdict can change while the analysis version stays 1, so
  the version tells nothing about changes before the release. No user holds a report of that
  time.

### Confirmation

Until the first release the test `the_rule_sets_pin_their_analysis_versions` pinned analysis version
1 for every rule set, the report tests `schema_version` 1.0, and `xtask/src/results.rs` wrote format 1.
The recorded real-footage results held analysis version 1 for every rule set. Since then the same
places hold the numbers of the current version.

## Pros and Cons of the Options

### Restart at the first release

All three numbers start again in the change that renames the tool, the last broad change before
the release.

* Good, because the first numbers a user sees are the first of a release.
* Bad, because every open branch that raises a version must take the new numbers on its rebase.

### Keep counting from where the numbers stand

The first release says schema 2.9 and analysis versions 14 to 37.

* Good, because nothing changes.
* Bad, because the numbers point to versions no user can see.

## More Information

The no-compatibility record named this choice as a separate decision. The recorded real-footage
results were recorded again in the same change, as
[docs/reference-set/real-footage.md](../reference-set/real-footage.md) describes.
