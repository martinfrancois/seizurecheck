---
status: accepted
date: 2026-12-24
decision-makers: ["implementing coding agent, under martinfrancois's instruction to bring the milestones to version 1.0.0; he has yet to confirm it"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# One library function checks a file

Narrowed by [ADR 0679](0679-seizurecheck-is-a-command-line-tool-and-no-rust-library.md): the function is there for the
command and its tests. Another program starts the command, so this record promises nothing to a front end that
calls the function.

## Context and Problem Statement

[ADR 0013](0013-command-line-program-with-a-library.md) chose a command with a reusable library inside,
so that a desktop or browser front end gives the same verdicts. The steps between a path and a report were
in the command alone: the refusal of a file whose container states a crop, of a still image and of a
file that changed during the check, what the decoder decided for the file, the second measurements of
interlaced files and of files that state a display gamma, and the mapping onto the report. A front end on
the three library crates had to copy them, and got a verdict where the command gives none when it
missed one ([issue 463](https://github.com/martinfrancois/seizurecheck/issues/463)).

Where do these steps go, and what does a front end call?

## Decision Drivers

* Each rule that decides whether a file gets a verdict exists once.
* A front end can't skip one of them by mistake.
* The command stays as fast: it builds the reports while the file is read a last time.
* The library writes nothing to the terminal, and no file but an unnamed temporary one in which the
  still frames of the HTML report wait
  ([ADR 0642](0642-bound-feature-film-memory-with-disk-spilled-stills-bitsliced-maps-and-allocator-tuning.md)).

## Considered Options

* A library in the package of the command
* A crate of its own between the libraries and the command
* The refusals in `seizurecheck-decode`

## Decision Outcome

Chosen option: "A library in the package of the command", because it gives one function to call without
moving the files, and a later move into a crate of its own changes nothing but the crate's name for a
caller.

* `seizurecheck::check(file, &CheckOptions)` gives `Checked` or `NoVerdict`. `Checked` holds the
  report, the notices of the summary, the exit code and the HTML report with its pictures.
* `check_with` also takes a `Progress`, which follows the check and gets its warnings, and a function
  that gets the `Checked` while the file is read a last time. When the file changed, what that function
  made is dropped and the caller gets `NoVerdict`. The command builds its report files there.
* The command is a separate crate of the package and sees only what the library makes public. It holds the
  options, the summary, the progress line and the writing of the report files.
* The steps themselves, such as the mapping onto the report, are private. Whoever needs the frames or the
  analysis alone uses `seizurecheck-decode` and `seizurecheck-core`, whose documentation says what is left to
  the caller.
* `CheckOptions` takes the ids of the rule sets and not the rule sets, whose limits a caller could change
  while the report still names the standard. It is `#[non_exhaustive]`: a caller changes what differs from
  the default, so a later option breaks nobody. The methods of `Progress` do nothing unless written, for the
  same reason.
* `RequestedRange::between` takes the texts of `--from` and `--to`. What only the command needs, such as the
  parsers of its other options, is public for the compiler and hidden in the documentation.
* `NoVerdict::refuses_the_file` says whether the file's content is the reason, and `NoVerdict::exit_code` gives
  the exit code of the command, 2 or 3
  ([ADR 0521](0521-a-refused-file-and-an-unfinished-run-have-exit-codes-of-their-own.md)). The library also
  looks again at a file before it refuses it, so a file that is still being copied is not refused.
* No rule set, or one selected twice, gives `NoVerdict` before the file is read. A file checked against
  nothing would have no failure and look like a pass.
* `CheckOptions::default()` checks the whole file against every rule set on one thread, as only the caller
  knows what else it runs ([ADR 0125](0125-the-command-analyses-on-one-thread-per-processor-and-the-core-on-one.md)).
* `Report` gives read access to its rule sets, its video and what it says of them, which a front end shows.

### Consequences

* Good, because a front end gives the verdicts of the command with one call.
* Good, because the compiler keeps the command from using a step that a front end can't.
* Bad, because a front end that depends on the package also builds the command's own dependencies, such as
  its option parser, until the library has a crate of its own.
* Bad, because a caller learns whether another file is needed, but tells a file that changed from too little
  memory only by the words of `NoVerdict`. An accessor for the reason can be added later without
  breaking a caller.
* Neutral, because the output of the command does not change.

### Confirmation

`crates/seizurecheck-cli/tests/library.rs` compares the refusal of a container crop and of a still image, and
the report of a flashing file, with those of the command. It also checks that a file that changes during the
check, a missing file, no rule set and a rule set selected twice get no verdict and that none of them counts as
a refusal of the file. The tests of the command run the built
program and did not change.

## Pros and Cons of the Options

### A library in the package of the command

`crates/seizurecheck-cli` gets a `src/lib.rs` next to its `src/main.rs`.

* Good, because nearly all records and pages that name the files stay right.
* Bad, because the name of the package says command where it means library.
  [ADR 0632](0632-the-library-is-called-seizurecheck.md) gives the library a name of its own.

### A crate of its own between the libraries and the command

A crate such as `seizurecheck-check` holds the steps, and the command depends on it.

* Good, because a front end builds only what it needs.
* Bad, because it moves about ten files at a time when several changes to them are under way, and no front
  end exists yet that would gain from it.

### The refusals in `seizurecheck-decode`

The decoder returns an error for a stated crop and for a still image.

* Good, because every caller of the decoder gets them.
* Bad, because the decoder can't see a file that changes after it was read, and the mapping onto the report
  would still be in the command.

## More Information

Look at the choice again when the first front end is written, such as the one of
[issue 392](https://github.com/martinfrancois/seizurecheck/issues/392), or when the crates are published
([ADR 0406](0406-the-library-crates-are-not-published-before-1-0-0.md)).
