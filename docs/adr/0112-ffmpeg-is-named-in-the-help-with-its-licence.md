---
status: accepted
date: 2026-11-14
decision-makers: ["implementing coding agent, under martinfrancois's autonomy rule of 2026-11-13"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# FFmpeg is named in the help with its licence

## Context and Problem Statement

seizurecheck links a decode-only LGPL build of FFmpeg into its binary
([ADR 0025](0025-lgpl-obligations-for-the-built-in-ffmpeg.md)). FFmpeg's legal checklist asks a
program that uses it to say so, for example in an about box. The spec of `--version` fixes its
output to the name and the tool version and nothing on standard error, and scripts may read it.
Where does the command say which FFmpeg it contains and under which licence?

## Decision Drivers

* The output of `--version` is a contract and stays one line.
* A user should learn from the program itself that it contains FFmpeg, which version, and under
  which licence.
* The version must come from the linked libraries, not from a hand-written string.

## Considered Options

* In `--help`, after the options
* In `--version`
* Only in the release files

## Decision Outcome

Chosen option: "In `--help`, after the options", because it is where a user looks for what the
program is, and it leaves `--version` as specified.

The last paragraph of `--help` gives `seizurecheck_decode::ffmpeg_version()`, says that FFmpeg is
built into the program and is under the GNU LGPL 2.1 or later, and links FFmpeg's legal page.

### Consequences

* Good, because `--version` stays one line for scripts.
* Neutral, because the release files still need FFmpeg's licence text, its source reference and
  its configure flags, as ADR 0025 says. This record does not replace them.

### Confirmation

`help_lists_every_rule_set_with_its_identifier_name_and_edition` in
`crates/seizurecheck-cli/tests/cli.rs` checks that the help names FFmpeg and the LGPL.

## Pros and Cons of the Options

### In `--help`, after the options

A paragraph under the list of rule sets.

* Good, because it is visible without a manual.

### In `--version`

A second line such as `FFmpeg 8.0, LGPL 2.1 or later`.

* Bad, because it breaks the spec of `--version`, and a script that compares the output would
  fail.

### Only in the release files

The licence and version only in files next to the binary.

* Bad, because a user with only the binary would not learn that it contains FFmpeg.
