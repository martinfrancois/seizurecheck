## Why

`cargo xtask reference-results --previous` compared with a previous file of format 1 too, which
holds the rule sets and their Trace digests but no per-video results. seizurecheck has no release, so
no release ever published such a file. martinfrancois decided that seizurecheck keeps no
compatibility with its own earlier states before the first release
([ADR 0318](../../../../docs/adr/0318-no-compatibility-with-an-earlier-seizurecheck-before-the-first-release.md)).

## What Changes

- With `--previous`, the command reads a file of its own format only and always writes both
  `changes` and `video_verdict_changes`.
- A previous file of another format, or one without `format_version`, is refused with a message
  that names the format the file has and the one the command reads.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `release-reference-results`: "Compare with the preceding release" becomes "Compare with the
  preceding release of the same format", which reads one format.

## Impact

`xtask/src/results.rs`, `docs/releasing.md`, ADR 0238 (narrowed by ADR 0318). No analysis rule,
analysis version, report, verdict or pinned digest changes.
