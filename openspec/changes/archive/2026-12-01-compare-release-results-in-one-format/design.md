## Context

The release workflow passes the `reference-results.json` of the latest release to
`cargo xtask reference-results --previous`. The file states its format in `format_version`. Format
2 added the per-video results; the command read format 1 too and then wrote `changes` alone.

## Goals / Non-Goals

**Goals:** read one format, and say plainly when the previous file has another.

**Non-Goals:** restarting the format number at the first release, which martinfrancois decides
together with `schema_version` and the analysis versions.

## Decisions

- The format check comes first, before any field of the previous file is read, so a file of
  another format gets the format message and no message about a missing field.
- The message prints the `format_version` value as JSON, or says that the file has none.

## Risks / Trade-offs

A file of format 1 written by a local build can no longer be compared. No release published one,
and the comparison exists for published releases.
