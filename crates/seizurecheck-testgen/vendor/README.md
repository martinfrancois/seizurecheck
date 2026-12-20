# Vendored Trace Center test media

`pse-test-media/` is a partial copy of the Trace Center's photosensitive epilepsy test media,
[traceRERC/pse-test-media](https://github.com/traceRERC/pse-test-media), at commit
[fad3a64](https://github.com/traceRERC/pse-test-media/commit/fad3a64250bc3f09df107e726fdf88dd121b0ff5)
of 2026-12-08.

- Licence: BSD-3-Clause, copyright 2025 TRACE RERC. The text is in
  [pse-test-media/LICENSE](pse-test-media/LICENSE). The rest of seizurecheck is Apache-2.0; `NOTICE`
  at the repository root names this copy.
- Content: `LICENSE`, `video_config.json`, every definition (`video_creation/<set>/<test>.json`)
  and list (`video_creation/<set>/<set>.csv`), and the masks and patterns the definitions name. The
  generator's Python code, the READMEs, the SVG drawings and the masks and patterns no definition
  uses are left out. The files are byte for byte the ones at that commit.
- Layout: the same paths as in Trace's repository, so the relative paths inside the definitions
  resolve unchanged.

Why the media are vendored instead of fetched when the tests run:
[ADR 0040](../../../docs/adr/0040-vendor-the-trace-center-test-definitions.md).

## Updating

1. Clone Trace's repository and pick the commit:

   ```sh
   git clone https://github.com/traceRERC/pse-test-media.git /path/to/pse-test-media
   ```

2. From the repository root, replace the copy and stage it:

   ```sh
   crates/seizurecheck-testgen/vendor/update-pse-test-media.sh /path/to/pse-test-media <commit>
   git add crates/seizurecheck-testgen/vendor/pse-test-media
   ```

3. Change the commit and its date at the top of this file. If Trace changed its licence, stop and
   ask the maintainer before going on.
4. Run `ci/run`. A new set, a new field or a new column stops the reader with an error that names
   it. A new set needs an entry, with the standards it tests, in `SETS` in
   `crates/seizurecheck-testgen/src/trace/mod.rs`.
5. Recompute both digest lists in `crates/seizurecheck-testgen/tests/data/` as its README says, and
   update the counts and contradictions that `tests/trace_expected.rs` pins. Say in the pull
   request what changed in Trace's media and why each pinned value moved.
