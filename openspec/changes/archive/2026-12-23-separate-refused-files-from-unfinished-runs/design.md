# Design

## Context

Every run without a verdict ends in one type, `NoVerdict`, which gave exit code 2.

## Goals / Non-Goals

**Goals:** the exit code alone says whether the file or the run is at fault, on every platform.

**Non-Goals:** a reason that a program can read. It can be added later without breaking anything.

## Decisions

- `NoVerdict` holds its cause, a refused file or an unfinished run, and each place that makes one
  names the cause. The crate that defines an error of the analysis or the decoder says whether it is
  about the file's content, in a match without a last arm for the rest, so an error added later does
  not compile until it is sorted.
- The decoder has an error of its own, `Interrupted`, for a failed read and for too little memory.
  It takes them from the error of the operating system that FFmpeg or the Rust standard library
  gives. `EIO` from FFmpeg counts as damage, since its readers also return it for a cut file. So
  after any fault the decoder asks FFmpeg's file reader whether a read failed, and that answer
  comes first.
- The second reading takes the SHA3-256 fingerprint again and compares it with the first, which is
  what a run already does after its analysis.

## Risks / Trade-offs

- A script that tests for exactly 2 misses the unfinished runs. The commit has a breaking change
  note.
- A refused file is read once more in full.
