---
status: accepted
date: 2026-12-28
decision-makers: [martinfrancois]
consulted: [implementing coding agent]
informed: [Future maintainers and coding agents working on this repository]
---

# seizurecheck is a command-line tool and no Rust library

## Context and Problem Statement

[ADR 0583](0583-from-1-0-0-the-library-promises-only-the-check-of-a-file.md) lets version 1.0.0 promise a small Rust
interface next to the command: the check of a file and reading its report. An agent chose that, and martinfrancois
had yet to confirm it. Once version 1.0.0 is out, taking the promise back needs a version 2.0.0.

Which ways to use seizurecheck does version 1.0.0 promise to other programs
([issue 728](https://github.com/martinfrancois/seizurecheck/issues/728))?

## Decision Drivers

* A program in any language should be able to use seizurecheck.
* After 1.0.0 every promised interface limits what a minor release can change.
* The analysis, the decoder and the report have to stay free to change.
* Nobody outside this repository has asked for a library.

## Considered Options

* The command alone
* The command and a small Rust interface
* The command and every public item of the crates

## Decision Outcome

Chosen option: "The command alone", because martinfrancois decided on 28 December 2026 that being a Rust library is
no goal and no specified feature of seizurecheck. A command is more universal: any application can start it.

* Version 1.0.0 promises the command line, the exit codes and the JSON report. The tool version covers these three.
* The crates are internal parts of the command, `publish = false` stays, and any release can change every Rust item.
* The split into crates and the library that the command calls stay as they are. They keep FFmpeg out of the
  analysis and let tests reach a rule directly
  ([ADR 0006](0006-start-the-workspace-with-a-core-library-and-a-command-line-crate.md),
  [ADR 0582](0582-one-library-function-checks-a-file.md)).
* What another program needs from seizurecheck becomes an option, an exit code or a field of the JSON report, and
  no Rust function.

### Consequences

* Good, because one interface serves every language, and its rules exist already
  ([ADR 0521](0521-a-refused-file-and-an-unfinished-run-have-exit-codes-of-their-own.md),
  [ADR 0060](0060-json-report-is-a-versioned-contract-with-a-generated-schema.md)).
* Good, because the inside of the program can change without a new major version.
* Bad, because another program has to start a process for each file and needs the program of the right platform.
* Bad, because another program gets no progress. The command shows it only as a line on a terminal and writes none
  when standard error goes to a pipe.
* Bad, because another program gets the still frames only inside the HTML report, whose form is not promised. The
  JSON report says which moments they show and holds no pictures. The library gave them no other way either.
* Bad, because a web page can't start a program. A version for the browser
  ([issue 392](https://github.com/martinfrancois/seizurecheck/issues/392)) needs a decision of its own.

### Confirmation

No specification in `openspec/specs/` has a requirement for a Rust program outside this repository. `CONTEXT.md`
defines a breaking change by the command, the JSON report and the exit code. `Cargo.toml` keeps `publish = false`,
and its comment names this record.

## Pros and Cons of the Options

### The command alone

Another program starts `seizurecheck`, reads its exit code and takes the results from the JSON report.

* Good, because it works from every language and from a script.
* Good, because a crash of the check can't end the program that started it.
* Bad, because progress and still frames are missing until the command gives them in a promised form.

### The command and a small Rust interface

Version 1.0.0 also promises the function that checks a file, its options and reading its report, as ADR 0583 says.

* Good, because a Rust program gets progress, and checks a file without starting a process.
* Bad, because it serves one language, and it has to build the pinned FFmpeg itself.
* Bad, because a second interface has to be tested, documented and kept stable for users nobody knows of.

### The command and every public item of the crates

Version 1.0.0 also promises the core, the decoder and the types of the report.

* Good, because a Rust program can build on any step, such as the analysis without the decoder.
* Bad, because nearly every change inside the program would have to be weighed as a break.

## More Information

This replaces ADR 0583. It narrows
[ADR 0013](0013-command-line-program-with-a-library.md),
[ADR 0032](0032-tool-version-and-analysis-version-per-standard.md),
[ADR 0357](0357-breaking-changes-stay-allowed-until-1-0-0.md),
[ADR 0406](0406-the-library-crates-are-not-published-before-1-0-0.md),
[ADR 0582](0582-one-library-function-checks-a-file.md) and
[ADR 0632](0632-the-library-is-called-seizurecheck.md) where they speak of library users.

Look at the choice again if people ask for a library in the issues.
