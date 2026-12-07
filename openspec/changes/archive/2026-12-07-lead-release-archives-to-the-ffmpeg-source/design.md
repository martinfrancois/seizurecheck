## Context

Each release of ffmpeg-decode-static holds the source archives of FFmpeg, dav1d and zlib and the
patch archive its build used. The pin names the release and the address of its archives.

## Goals / Non-Goals

**Goals:** an archive leads to the exact source of its FFmpeg and to the steps to rebuild with a
changed one; the release page says the same.

**Non-Goals:** the notices of files under other licences inside FFmpeg, which come with the next
FFmpeg build (issue 399).

## Decisions

- The pin gets `sources`, the release page with a `{release}` placeholder, beside `url`, so a move
  to another build changes both in one place.
- `README.txt` keeps two placeholders that `dist` fills; a template without one is refused, so an
  edit cannot drop where the source is.
- The release notes paragraph comes from an xtask command and not from the workflow, so the same
  pin and a test decide its text.

## Risks / Trade-offs

The source lives in the other repository. A written rule in `docs/agents/dependencies.md` keeps a
linked release of it from being deleted; nothing checks it.
