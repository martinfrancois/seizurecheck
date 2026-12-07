## Context

The FFmpeg build writes `licenses/FFmpeg-NOTICES.txt` from the files its build compiled, and its
build fails when a compiled file names the GPL or a licence it cannot tell. It writes
`licenses/dav1d-NOTICES.txt` from every C, header and assembler file of dav1d's `src/` and
`include/`, and fails on such a file under terms other than BSD 2-Clause, ISC or the public
domain. `cargo xtask dist` already copies every file of `licenses/`.

## Goals / Non-Goals

**Goals:** every archive carries the notices its program needs, and a build without them cannot
become an archive.

**Non-Goals:** reading the licences of FFmpeg's or dav1d's files here; the FFmpeg build does it
and records how in its own repository.

## Decisions

- `dist` checks for `FFmpeg-NOTICES.txt` and `dav1d-NOTICES.txt` by name, so a pin to an older
  build fails instead of shipping without notices.
- musl's `COPYRIGHT` is a file in `release/`, chosen by the target name `*-linux-musl`, since
  Rust's musl targets bundle musl and no build step of this repository downloads it.

## Risks / Trade-offs

The copy of musl's notice can go stale when Rust moves to another musl. A rule in
`docs/agents/dependencies.md` makes the pull request that raises Rust check it; nothing checks it
automatically.
