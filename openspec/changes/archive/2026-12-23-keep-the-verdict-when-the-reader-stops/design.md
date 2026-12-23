# Design

## Context

Rust programs ignore the SIGPIPE signal, so a write to a pipe without a reader returns an error of
the kind `BrokenPipe`. On Windows the standard library gives the same kind for
`ERROR_BROKEN_PIPE` and `ERROR_NO_DATA`. The command treats it as any other failed write
(ADR 0107).

## Goals / Non-Goals

**Goals:** a closed pipe changes neither the exit code nor the reports, on every platform.

**Non-Goals:** which exit code any other failed write gets.

## Decisions

- One function, `write_out`, writes text to standard output and gives `Ok` for `BrokenPipe`. The
  summary, the JSON report, the help and the version all go through it, so they behave alike.
- The test hands the command a pipe whose reader is already gone, made with `std::io::pipe`. It
  needs no shell and no timing, and it runs on all three platforms.

## Risks / Trade-offs

- A program that reads `--json -` and crashes partway holds half a report while seizurecheck exits
  with 0 or 1. The verdict in the code is still the file's, and the reader knows that it crashed.
