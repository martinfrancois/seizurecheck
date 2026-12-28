---
status: accepted
date: 2026-12-24
decision-makers: ["coding agent that coordinates the milestones to version 1.0.0 for martinfrancois, who has yet to confirm it"]
consulted: [interface review for issue 728, implementing coding agent]
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# The library is called seizurecheck, and the command names its own options

Narrowed by [ADR 0679](0679-seizurecheck-is-a-command-line-tool-and-no-rust-library.md): the library is internal to the
command, and its name and messages are no promise to other programs.

## Context and Problem Statement

[ADR 0582](0582-one-library-function-checks-a-file.md) puts the check of a file into a library in the package of
the command, `seizurecheck-cli`. Cargo then calls the library `seizurecheck_cli`, though nothing in it is about a
command line. From version 1.0.0 that name is part of the promise of
[ADR 0583](0583-from-1-0-0-the-library-promises-only-the-check-of-a-file.md).

The messages of `NoVerdict` were the lines the command prints. They started with the name of the program and told
the caller to use `--memory` or `--from and --to`. A front end showed its user options that it does not have.

What is the library called, and in whose words does it speak?

## Decision Drivers

* Code that uses the library reads as what it does.
* The change touches little, since the crates are not published before 1.0.0
  ([ADR 0406](0406-the-library-crates-are-not-published-before-1-0-0.md)).
* The command keeps telling its user which option to change.

## Considered Options

* Name the library `seizurecheck` and keep the package
* Rename the package too
* Move the library into a package of its own

## Decision Outcome

Chosen option: "Name the library `seizurecheck` and keep the package", because it takes one line in `Cargo.toml` and
a caller writes `seizurecheck::check`.

* The package stays `seizurecheck-cli`. Its library and its program are both called `seizurecheck`, as Cargo does by
  itself for a package of that name.
* `NoVerdict` names a setting: the memory limit, the time range, the rule sets. The command puts its own name before
  the message and hands the library the options that set each one, so its user still reads `--memory`. What it hands
  over is hidden in the documentation, as it is for the command alone.
* The advice for a cut with ambiguous frame times comes from the decoder and says "check a time range of the
  original file", for a caller and for the command.
* The command puts `--from and --to: ` before a reason that the two make no range, or that the file can't place a
  timecode or a frame number. For a range counted in frames that now reads "--from and --to: the time range counts
  frames, but the file states no frame rate". Any other reason about the range, such as one that starts after the
  end of the file, names no option, as before.

### Consequences

* Good, because a front end can show a message as it is.
* Good, because renaming the package at the first publication changes no line of code that uses the library.
* Bad, because the package and its library have different names until then. Who adds the dependency writes
  `seizurecheck-cli` and uses `seizurecheck`.
* Bad, because the advice from the decoder no longer tells the user of the command which options give a time range.
  They have to look them up in `--help`.
* Neutral, because `cargo doc` documents the library and leaves out the program of the same name.

### Confirmation

`a_message_names_a_setting_and_no_option_of_the_command` in `crates/seizurecheck-cli/tests/library.rs` reads the
messages of a caller. `tests/cli.rs` and `tests/time_range.rs` beside it read those of the command.

## Pros and Cons of the Options

### Name the library `seizurecheck` and keep the package

`[lib] name = "seizurecheck"` in the `Cargo.toml` of `seizurecheck-cli`.

* Good, because no path, script or release step changes.
* Bad, because of the two names.

### Rename the package too

The package `seizurecheck-cli` becomes `seizurecheck`, with its folder.

* Good, because there is one name.
* Bad, because the checks, the release, the generators of the fixtures and about 30 pages name the package, and
  nobody outside the repository depends on it yet.

### Move the library into a package of its own

A package `seizurecheck` holds the library, and `seizurecheck-cli` the command.

* Good, because a front end would not build the option parser.
* Bad, for the reasons in ADR 0582.
