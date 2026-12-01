# Tasks

## 1. Tests first

- [x] 1.1 37 fixtures in `generate.sh`, their rows in `digests.txt` and their notes in the
      fixtures README
- [x] 1.2 `tests/decode/macroblock_syntax.rs` and the two command tests in `cli.rs`, failing
      against the FFmpeg build v9.0.2-3 for the 15 files it decodes

## 2. Implementation

- [x] 2.1 The fourth patch of the FFmpeg build and its release
- [x] 2.2 `ffmpeg-pin.toml` names the release and the digest of each archive
- [x] 2.3 The decoder and command tests pass with the pinned release, and
      `openspec validate refuse-forbidden-mpeg-macroblock-syntax --strict` passes

## 3. Records

- [x] 3.1 ADR 0309, `docs/README.md`, the macroblock inventory, the passage in ADR 0183 and the
      row of `docs/what-a-pass-does-not-cover.md`

## Workflow follow-up

- Archive the change in the same pull request.
- Run the full `ci/run` on the archived tree before the merge.
