---
status: superseded by [ADR 0679](0679-seizurecheck-is-a-command-line-tool-and-no-rust-library.md)
date: 2026-12-24
decision-makers: ["coding agent that coordinates the milestones to version 1.0.0 for martinfrancois; he has yet to confirm it"]
consulted: [interface review for issue 728, implementing coding agent]
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# From 1.0.0 the library promises only the check of a file

Superseded by [ADR 0679](0679-seizurecheck-is-a-command-line-tool-and-no-rust-library.md): version 1.0.0
promises the command line, the exit codes and the JSON report, and no Rust interface.

## Context and Problem Statement

[ADR 0032](0032-tool-version-and-analysis-version-per-standard.md) puts the library interface under the tool
version, next to the command line and the JSON report.
[ADR 0406](0406-the-library-crates-are-not-published-before-1-0-0.md) suspends that until 1.0.0 and asks for
another look then. Nothing says which part of the library is meant, so from 1.0.0 it would be all of it: every
public module of the core, among them single steps of the analysis, the decoder and every type of the report.
The core keeps many of its enums exhaustive on purpose
([ADR 0148](0148-the-mapping-matches-the-cores-enums-without-a-wildcard-arm.md)). A new kind of warning would
then be an addition in the JSON report and a version 2.0.0 for the library.

Which Rust interface does version 1.0.0 promise
([issue 728](https://github.com/martinfrancois/seizurecheck/issues/728))?

## Decision Drivers

* The analysis, the decoder and the report can keep changing after 1.0.0.
* A front end gets every verdict the command gives, and can rely on how it gets it.
* An addition to the JSON report is not a breaking change of the library.
* Nobody outside this repository has asked for more.

## Considered Options

* The check of a file and reading its report
* Every public item of the library crates
* No Rust interface

## Decision Outcome

Chosen option: "The check of a file and reading its report", because a front end needs no more since
[ADR 0582](0582-one-library-function-checks-a-file.md), and everything else can still change.

From version 1.0.0 the tool version covers these parts of the library:

* What the documentation of the `seizurecheck` crate shows: `check` and `check_with`, their options, result,
  error and progress types, the ids of the rule sets and the exit codes.
* `Report::to_json`, whose form has its own rules
  ([ADR 0060](0060-json-report-is-a-versioned-contract-with-a-generated-schema.md)).
* Reading a `Report`: its methods that return a part of it, and the fields and reading methods of what they
  return, such as `Time::seconds`. A new field and a new method are additions, as they are in the JSON report, so
  a caller builds no such value itself. The types are in `seizurecheck::report`, so a caller needs no second
  dependency to name one.

A new variant of an enum is an addition too, in a report and in the documented items of `seizurecheck`, such
as a new way to state the viewing condition. A caller therefore gives a `match` an arm for what it does not know.

Everything else can change in any release: `seizurecheck-core` and `seizurecheck-decode`, building a `Report`,
the functions and constants of `seizurecheck::report` and its types for the pictures of the HTML report, and the
items of `seizurecheck` that its documentation hides because only the command uses them. The texts of errors,
notices and progress steps are for people and can change too.

The crates stay unpublished, so `publish = false` stays. A program outside this repository depends on a tag of
it. It sets `FFMPEG_DIR` to the pinned FFmpeg build itself, because this repository's Cargo configuration does
not reach it.

### Consequences

* Good, because a new kind of warning or a new measurement needs no new major version.
* Good, because a front end has a short list of what it can rely on.
* Bad, because a program that measures its own frames with `seizurecheck-core` gets no promise. It has to
  follow each release.
* Bad, because the compiler does not enforce the rule on new variants: a caller without an arm for them stops
  compiling after an addition.
* Neutral, because nothing changes before 1.0.0, when every interface may still break
  ([ADR 0357](0357-breaking-changes-stay-allowed-until-1-0-0.md)).

### Confirmation

`crates/seizurecheck-cli/tests/library.rs` uses the library as another crate does, through its documented
items alone. "Breaking change" in `CONTEXT.md` names the promised part.

## Pros and Cons of the Options

### The check of a file and reading its report

The promise covers the documented items of `seizurecheck` and what a `Report` gives to its reader.

* Good, because one crate holds what is promised.
* Bad, because the line between promised and not is drawn in words and in hidden documentation, as the command
  is a crate of its own and needs some items to be public.

### Every public item of the library crates

The promise covers all that ADR 0032 can be read to mean: the core, the decoder, the report and the check.

* Good, because a program can build on any step.
* Bad, because each change of a step, also one that no verdict shows, has to be weighed as a break.

### No Rust interface

Version 1.0.0 promises the command line, the exit codes and the JSON report alone.

* Good, because nothing binds later changes.
* Bad, because a front end would have only the command and its JSON report, without progress and without the
  still frames.

## More Information

Look at the choice again when a program outside this repository needs the analysis without the decoder, or
when the crates are to be published.
