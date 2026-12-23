# Design

## Context

A caller of the libraries prints an error by its message alone, or walks `source()` and prints every
message. Each wrapping variant has to choose which of the two gives the cause.

## Goals / Non-Goals

Give each cause once in a chain, and keep the command's messages whole. Finding a class of error for each
refusal is a non-goal: the exit codes of the command are a change of their own.

## Decisions

- An error that wraps another names what failed and returns the other from `source()`.
- `PresentationDecodeError` adds no words to an error of the decoder or the core, so it passes on both
  the message and the source of the error it holds.
- The command joins a chain with ": " where it writes why there is no verdict.
- The reason that threads did not start is kept as text, because it comes from two kinds of error, those of
  rayon and those of the standard library.

ADR 0581 records the options and the reasons.

## Risks / Trade-offs

A caller that prints only the message loses the cause of the wrapping errors.
