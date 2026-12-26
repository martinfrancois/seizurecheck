---
status: accepted
date: 2026-12-23
decision-makers: [implementing coding agent]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# The pipeline example is a Node program that reads standard output

Narrowed by [ADR 0630](0630-one-list-with-ids-names-everything-a-pass-leaves-out.md): the example reads
one list, `not_covered`, and accepts its entries by id.

## Context and Problem Statement

A service that checks uploaded videos has to combine the exit code with the JSON report: a pass with
warnings exits with 0, and only the report says what a pass leaves out.
[Issue 850](https://github.com/martinfrancois/seizurecheck/issues/850) asks for a page with one
worked example that gives one of four outcomes, held by a test. In which language is the example,
where does it get the report from, and which passes does it let through without a person?

## Decision Drivers

* The test runs the example as the page prints it, on every platform the tests run on.
* The report of an earlier run must never be read as the report of this one.
* A mistake in the service or an update of seizurecheck must never turn into a pass.
* The outcome "pass" must stay useful: a rule under which no video reaches it helps nobody.

## Considered Options

* A Node program that reads the report from standard output
* A Python program
* A shell script with jq
* A program that reads the report from a file

## Decision Outcome

Chosen option: "A Node program that reads the report from standard output", because Node is already
one of the pinned tools of the checks, where OpenSpec needs it, so the test adds no tool, and with
standard output there is no path at which an old report can lie.

* The example lets a pass through only when the report has a major version it was written for, holds
  each rule set it asked for and no other, and agrees with the exit code. Otherwise it gives no
  verdict.
* `not_checked` has an entry in every report today, some flashes on an object that moves across the
  picture. So the example holds a list of the entries the service accepts, by their words. An update
  that changes the words or adds an entry sends every pass to a person until somebody has read it.
* A warning, fields that were not measured, empty frame slots, an unstated length, a start left out
  and dropped pictures also send a pass to a person. The issue names the first two. The report says
  of the others that a pass says nothing about them.
* The example ends with code 0 for "pass" alone, so a shell that chains a publishing step after it
  publishes nothing else.

### Consequences

* Good, because the test runs the text of the page and holds its field names against the schema of
  the report and its exit codes against the README's.
* Good, because the example needs no package, only Node.
* Bad, because a service in another language has to translate about 95 lines.
* Bad, because the major version in the example changes with every breaking change of the report. The
  test fails until it does.
* Bad, because each new gap is another field of the report, and a program written before it reads the
  report as a plain pass. [Issue 928](https://github.com/martinfrancois/seizurecheck/issues/928)
  asked for one list of every gap with stable identifiers, and ADR 0630 added it.
* Bad, because a service that takes MPEG transport streams gets "pass that needs attention" for each
  one, since such a file never states its length. It can drop that condition.

### Confirmation

`crates/seizurecheck-cli/tests/pipeline.rs` runs the example on a file for each outcome, beside
reports left by an earlier run, and with a missing program, an exceeded time limit, a report that is
too long, one of another version and one that lacks a rule set.

## Pros and Cons of the Options

### A Node program that reads the report from standard output

About 95 lines with `spawnSync` and `JSON.parse` of Node's own library, run with `--json -`.

* Good, because `mise.toml` pins Node and the CI image has it. GitHub's images for macOS and Windows
  have it too.
* Good, because `spawnSync` has a time limit and a limit on the output.
* Bad, because a report is held in memory as text and once more as an object.

### A Python program

The same with `subprocess` and `json`, a language that much video tooling is written in.

* Good, because more readers who work with video know it.
* Bad, because the CI image has no Python 3, so the test would need one more package in the image.

### A shell script with jq

An `sh` script that calls jq on the report, as
[the guide](../reading-the-output.md#exit-codes) does for warnings.

* Good, because it is short.
* Bad, because Windows has neither, a time limit needs `timeout`, which macOS lacks, and a service
  is rarely written in it.

### A program that reads the report from a file

`--json PATH` with a new temporary folder for each check.

* Good, because the HTML report can go into the same folder.
* Bad, because the program must make and remove the folder, and a program that uses a fixed path
  instead reads the last file's report after a run that wrote none.

## More Information

The exit codes are those of
[ADR 0521](0521-a-refused-file-and-an-unfinished-run-have-exit-codes-of-their-own.md). Look at the
language again when the checks no longer need Node.
