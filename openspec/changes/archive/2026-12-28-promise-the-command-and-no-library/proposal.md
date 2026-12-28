# Proposal

## Why

seizurecheck is a command-line tool. Being a Rust library for other programs is no goal of it, because any application
can start a command. One requirement still said what a program outside this repository gets from the library, and the
documentation announced a Rust interface for version 1.0.0.

## What Changes

- The requirement on the words of a reason for no verdict covers the command alone. The scenario of a front end that
  calls the library is gone.
- The requirement on the presentation of fields names seizurecheck in place of "the library", and the one on
  unsupported decoding names the decoder in place of "the public API".
- The glossary, the crate documentation and the descriptions of the crates present the library as an internal part of
  the command.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `command-line`: whose reasons for no verdict are specified.
- `field-presentation`: what provides the adapter.
- `decoding`: what returns the error for an operation that FFmpeg does not support.

## Impact

The command, its exit codes, its verdicts and its reports stay the same. In the JSON Schema the description of
`caller_declared` has other words. A Rust program that calls the crates gets no promise.
