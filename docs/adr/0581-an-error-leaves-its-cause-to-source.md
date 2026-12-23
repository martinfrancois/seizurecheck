---
status: accepted
date: 2026-12-24
decision-makers: ["implementing coding agent, under martinfrancois's instruction to bring the milestones to version 1.0.0; he has yet to confirm it"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# An error leaves its cause to source()

## Context and Problem Statement

Some errors of the libraries hold another error. Three of them wrote the inner message into their own
and also returned the inner error from `Error::source`, so a caller that prints the chain read the same
sentence up to three times. A fourth wrote it and had no source. The error for threads that did not
start dropped the operating system's reason altogether
([issue 465](https://github.com/martinfrancois/seizurecheck/issues/465)).

Where does an error give the cause it knows?

## Decision Drivers

* A caller that walks the chain reads each message once.
* The command loses no word of its messages.
* All library crates follow one rule.

## Considered Options

* The cause in `source()` alone
* The cause in the message alone
* The cause in both

## Decision Outcome

Chosen option: "The cause in `source()` alone", because a caller can then print the chain, or pick out the
inner error by its type, and the documentation of `std::error::Error` asks for one of the two.

* An error that wraps another names what failed, such as "the format can't be analysed", and returns the
  other from `source()`.
* `PresentationDecodeError` holds an error of the decoder or the core and has nothing to add. It passes
  on the message and the source of that error, as if it were not there.
* An error that keeps only text, such as what FFmpeg logged or why the system started no thread, has it in
  the message. There is no inner error to return.
* The command writes the chain joined with ": " in `crates/seizurecheck-cli/src/no_verdict.rs`.
  `NoVerdict::file` and `NoVerdict::run` take an error or words, not anything that prints, so an error
  given to them always brings its causes.
* A position in an error value counts from 0 and its message from 1, in the core as in the decoder.

### Consequences

* Good, because a reporter that prints chains, such as `anyhow`, shows each cause once.
* Bad, because a caller that prints an error with `{}` alone does not see the cause.
* Neutral, because `AnalysisError` is no longer `Copy`, as it holds the reason threads did not start.

### Confirmation

`an_error_chain_holds_each_message_once` in `crates/seizurecheck-decode/tests/decode/refusals.rs` walks
the chain of each wrapping error. `an_error_is_written_with_each_cause_once` in
`crates/seizurecheck-cli/src/no_verdict.rs` checks what the command prints.

## Pros and Cons of the Options

### The cause in `source()` alone

The message of the outer error ends where the inner error begins.

* Good, because the inner error stays a value that a caller can match.
* Bad, because every place that prints an error has to walk the chain.

### The cause in the message alone

The outer message holds the inner one, and `source()` returns nothing.

* Good, because `{}` prints everything.
* Bad, because a caller that wants the inner error has to take the outer one apart by its variants.

### The cause in both

The outer message holds the inner one, and `source()` returns the inner error too.

* Good, because every way to print an error shows the cause.
* Bad, because the usual way to print a chain shows it once per level.
