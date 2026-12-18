# Tasks

## 1. Tests first

- [x] 1.1 The raw DV row in `every_container_on_the_list_is_read` and
      `dv_dvcpro50_and_dvcpro_hd_are_read_from_raw_dv_mov_and_avi` in
      `crates/seizurecheck-decode/tests/decode/facts.rs`
- [x] 1.2 The seven DV fixtures in `crates/seizurecheck-decode/tests/fixtures/generate.sh`, their
      digests and their note in the fixture README
- [x] 1.3 `a_raw_dv_file_gets_the_note` in
      `crates/seizurecheck-decode/tests/decode/unstated_length.rs`

## 2. Implementation

- [x] 2.1 `dv` in `CONTAINERS` in `crates/seizurecheck-decode/src/ffi/mod.rs`, after a check that
      FFmpeg's raw DV reader opens no other file
- [x] 2.2 `dv` in `LENGTH_UNSTATED` in the same file

## 3. Documentation

- [x] 3.1 The list of containers in ADR 0079 and in the README's "What it reads"
- [x] 3.2 Raw DV among the formats that state no length in `docs/reading-the-output.md` and
      `docs/what-a-pass-does-not-cover.md`

## Workflow follow-up

- The change is archived in the same pull request.
