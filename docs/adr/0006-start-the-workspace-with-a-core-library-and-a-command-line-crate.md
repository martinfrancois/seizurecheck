---
status: accepted
date: 2026-11-13
decision-makers: ["implementing coding agent, under martinfrancois's instruction to decide alone what is easy to change"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# Start the Cargo workspace with a core library and a command-line crate

## Context and Problem Statement

seizurecheck will have an analysis part that decides the verdicts, a decoding part that links FFmpeg,
a report part, the `seizurecheck` command and a generator for synthetic test videos. The analysis must
give the same verdict on every platform, and martinfrancois wants to keep the way open to run it in
a browser later. FFmpeg can't go there, and decoder differences must not reach the verdict logic.
The first pull request contains none of that code. How should the Rust code be laid out from the
start, and how much of the layout should exist before there is code to put in it?

## Decision Drivers

* The analysis must be buildable and testable without FFmpeg, and for WebAssembly later.
* Lint rules and the toolchain version are set in one place for all crates.
* No speculative code: a crate exists when something needs it.
* Development tools must not become dependencies of what users install.

## Considered Options

* A workspace with `seizurecheck-core`, `seizurecheck-cli` and an `xtask` crate, more crates when needed
* One crate with modules
* A workspace with all five planned crates from the start

## Decision Outcome

Chosen option: "A workspace with `seizurecheck-core`, `seizurecheck-cli` and an `xtask` crate, more crates
when needed", because the boundary that matters most, analysis without FFmpeg, is then enforced by
the dependency graph from the first commit, and nothing empty has to be maintained.

### Consequences

* Good, because `seizurecheck-core` can't call FFmpeg by accident: the dependency would have to be
  added to its `Cargo.toml`, where a review sees it.
* Good, because `[workspace.lints]` and `[workspace.package]` in the root `Cargo.toml` give every
  crate the same lint rules, edition and licence.
* Good, because the record checker's three libraries are dependencies of `xtask` only.
* Bad, because the planned crates `seizurecheck-decode`, `seizurecheck-report` and `seizurecheck-testgen` are
  only a plan. Whoever adds the first of them may find a better split, and then writes a record
  that supersedes this one.
* Neutral, because `seizurecheck-cli` reads its arguments by hand for now. With one flag there is
  nothing for an argument parser to do. The change that adds the first real option chooses a
  parser.
* Neutral, because until analysis exists every call except `--version` exits with code 2, the
  code martinfrancois set for a file that could not be analysed. Code 1 would read as a failed
  standard, and a code of its own would have to change again later. The requirement is in
  `openspec/specs/command-line/spec.md` and goes when analysis arrives.

### Confirmation

The root `Cargo.toml` lists the members `crates/seizurecheck-core`, `crates/seizurecheck-cli` and `xtask`,
plus the crates added later with their first code, such as `crates/seizurecheck-testgen`. `crates/seizurecheck-core/src/lib.rs` starts with `#![forbid(unsafe_code)]` and its crate
documentation says it must not depend on FFmpeg. `cargo tree -p seizurecheck-core` shows no FFmpeg
binding.

## Pros and Cons of the Options

### A workspace with `seizurecheck-core`, `seizurecheck-cli` and an `xtask` crate, more crates when needed

A Cargo workspace with three members: `seizurecheck-core`, the library that will hold the analysis
without FFmpeg and without `unsafe`, `seizurecheck-cli`, which builds the `seizurecheck` binary, and
`xtask`, which holds development commands and is never published or installed. Decoding,
reporting and test generation get their own crates when their first code is written.

* Good, because the core's independence from FFmpeg is a fact of the build.
* Good, because each later crate arrives together with the code and tests that justify it.
* Bad, because moving code between crates later costs more than moving it between modules.

### One crate with modules

A single `seizurecheck` crate, with analysis, decoding, reporting and the command as modules.

* Good, because it is the simplest layout and the fastest to build.
* Bad, because nothing stops the analysis module from using a decoder type, and a WebAssembly
  build would need feature flags around everything that touches FFmpeg.
* Bad, because the record checker's libraries would sit beside the tool's own dependencies.

### A workspace with all five planned crates from the start

The workspace above plus empty `seizurecheck-decode`, `seizurecheck-report` and `seizurecheck-testgen` crates.

* Good, because the whole plan is visible in the directory tree.
* Bad, because three crates would hold nothing but a manifest and a comment, and each still needs
  its lints, its documentation and a place in every check.
* Bad, because the split between them is a guess until code exists.

## More Information

Where the decision comes from: the five-crate plan is the implementing coding agent's proposal
from the planning interview of 2026-11-13. martinfrancois chose Rust and a built-in FFmpeg behind a
small interface, and did not rule on the crate layout. He told the agents in that interview
(19:24 UTC) to work on their own and to decide and report later whatever is easy to change. This
record is that report.

`unsafe_code` is denied for the whole workspace and forbidden in `seizurecheck-core`. A later crate
that binds FFmpeg allows it with an attribute at the one site that needs it, and says there why
the call is sound.
