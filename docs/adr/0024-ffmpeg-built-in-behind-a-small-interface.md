---
status: accepted
date: 2026-11-13
decision-makers: [martinfrancois]
consulted: [implementing coding agent]
informed: [Future maintainers and coding agents working on this repository]
---

# A pinned, decode-only FFmpeg built into the program, behind a small interface

## Context and Problem Statement

FFmpeg decodes almost every video format, and seizurecheck needs it for "any kind of content". The
question is how the program attaches to it. A built-in FFmpeg means compiling it for three platforms
and depending on a Rust binding, `ffmpeg-next`, whose single maintainer calls it "maintenance mode";
it released 9.1.0 on 2026-11-11, and a fork, `ffmpeg-the-third`, exists as a fallback. A separate
`ffmpeg` program means reading raw frames through a pipe: at 4K, 10-bit and 60 frames per second
about 1.5 GB per second, untested on Windows. How does seizurecheck get its frames?

## Decision Drivers

* The same video must give the same verdict everywhere
  ([ADR 0007](0007-definite-verdict-per-standard-and-version.md)).
* One download that works, for non-developers.
* Timestamps, colour information and interlace flags must be exact, not parsed from log text.
* The analysis must stay usable without FFmpeg, for a later browser front end.

## Considered Options

* FFmpeg built into the program
* FFmpeg as a separate program

## Decision Outcome

Chosen option: "FFmpeg built into the program", because a pinned built-in decoder is the only way to
guarantee that every release decodes a video the same way, and people download one file.

A decode-only FFmpeg is compiled into the binary, pinned to an exact version, through the
`ffmpeg-next` binding. Three controls contain the risks:

- Decoding stays behind a small interface. The analysis core never touches FFmpeg, so the binding
  can be swapped and a browser front end can feed frames from the browser's own decoder.
- The three-platform build comes first, before any analysis code depends on it.
- Renovate tracks the pinned FFmpeg version, so decoder security fixes arrive as update pull
  requests.

Origin: interview decision by martinfrancois, Q13, 2026-11-13. His answer
([copyedited](../design-interview-2026-11-13.md#how-this-page-was-made), 18:47:21 UTC):

> 1

This was the agent's recommendation, including the three controls.

### Consequences

* Good, because every release decodes with the same FFmpeg and frame metadata comes from the API.
* Good, because the analysis crate has no FFmpeg dependency ([ADR
  0006](0006-start-the-workspace-with-a-core-library-and-a-command-line-crate.md)).
* Bad, because compiling FFmpeg for Linux, macOS and Windows is the hardest part of the build;
  [ADR 0030](0030-ffmpeg-helper-repo-and-platform-verification.md) moves it into a public helper repository.
* Bad, because the binding has one maintainer; the interface keeps a switch to the fork or another
  binding contained.
* Neutral, because building FFmpeg in brings LGPL obligations
  ([ADR 0025](0025-lgpl-obligations-for-the-built-in-ffmpeg.md)).

### Confirmation

`cargo tree -p seizurecheck-core` shows no FFmpeg binding. The decoding crate exposes frames through a
trait that the analysis consumes, and tests feed the analysis from generated frames without FFmpeg.
The FFmpeg version is pinned in one place that Renovate updates.

## Pros and Cons of the Options

### FFmpeg built into the program

A decode-only FFmpeg compiled into the `seizurecheck` binary, pinned to an exact version and reached
through the `ffmpeg-next` binding.

* Good, because of one download, the same decoder in every release, and exact metadata.
* Bad, because of the build effort and the binding's maintenance risk.

### FFmpeg as a separate program

seizurecheck starts the `ffmpeg` executable and reads raw frames from a pipe.

* Good, because the build is the simplest, it needs no linking at all, and it works with whatever
  FFmpeg the user has.
* Bad, because people need two programs, and timestamps and colour arrive as log text to parse.
* Bad, because verdicts could differ between FFmpeg versions for decoders that are not bit-exact,
  such as MPEG-2.

## More Information

Decoding stack facts and the binding's status: [language and decoding
stack](../research/language-and-decoding-stack.md). Interview trace: [design
interview](../design-interview-2026-11-13.md), Q13.
