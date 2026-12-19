# Design

## Context

The command opens the video for its fingerprint, for decoding and again to check that the
bytes still match the fingerprint.

## Goals / Non-Goals

Reject pipes before the command waits for a writer or consumes any data. Keep the existing
order of checks on the report paths. Reading a live stream stays outside the scope of the
command.

## Decisions

In `open_input_file`, use `std::fs::metadata` before `File::open`. It follows links, so the
target of `/dev/stdin` decides whether the command proceeds. Return `NoVerdict::file` for a
non-regular file and keep the operating system's reason if the metadata lookup fails.

## Risks / Trade-offs

The path can change between the metadata lookup and the open. The command still checks
the fingerprint after decoding.
