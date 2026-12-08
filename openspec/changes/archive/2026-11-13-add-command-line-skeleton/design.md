# Design

## Context

The workspace is new. martinfrancois decided how the finished command behaves: exit code 0 when
every selected standard passes, 1 when any fails, and 2 when the tool could not analyse the file, so
that an unreadable file never looks like a pass. None of the analysis exists yet.

## Goals / Non-Goals

**Goals:**

- A `seizurecheck` binary that builds on Linux, macOS and Windows with no system library.
- A first behaviour that is true today and stays compatible with the decided exit codes.
- Tests that run the built binary, the same way a user does.

**Non-Goals:**

- Reading a video, choosing standards, or printing a report.
- `--help`, subcommands, or any option besides `--version`.
- Choosing an argument parser.

## Decisions

- **Exit code 2 for everything that is not the version report.** The early build can't analyse
  any file, which is the case code 2 already stands for. Considered: code 1 (would read as "the
  video failed a standard") and a new code such as 64 (a script written against this build would
  then need changing later).
- **Arguments are read by hand.** The command compares its arguments with `--version`. A parser
  library would add a dependency and several transitive ones for one flag. The change that adds
  the first real option picks the parser and can replace this code in a few lines.
- **`--version` must be the only argument.** `seizurecheck --version video.mp4` is not a version
  request, because a script that passes a file must never get exit code 0 from this build.
- **The message goes to standard error and names the consequence**: "analysis is not implemented
  yet, so no video was checked". Standard output stays empty so that nothing downstream mistakes
  it for a report.
- **The version comes from the crate version**, which every crate inherits from
  `[workspace.package]`, so the number exists in one place.

## Risks / Trade-offs

- Someone may run this build on a real video and expect a result. The exit code, the message and
  the README's status section all say that nothing was checked.
- The requirement "No verdict before analysis exists" is temporary. The change that adds analysis
  must remove it in its spec delta, and `openspec validate` will not remind anyone. The proposal
  of this change says so under Impact.
