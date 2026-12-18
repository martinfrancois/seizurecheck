# Tasks

## 1. Tests first

- [x] 1.1 The raw DV row in `every_container_on_the_list_is_read` and
      `dv_dvcpro50_and_dvcpro_hd_are_read_from_raw_dv_mov_and_avi` in
      `crates/seizurecheck-decode/tests/decode/facts.rs`
- [x] 1.2 The seven DV fixtures in `crates/seizurecheck-decode/tests/fixtures/generate.sh`, their
      digests and their note in the fixture README

## 2. Implementation

- [x] 2.1 `dv` in `CONTAINERS` in `crates/seizurecheck-decode/src/ffi/mod.rs`, after a check that
      FFmpeg's raw DV reader opens no other file

## 3. Documentation

- [x] 3.1 The list of containers in ADR 0079 and in the README's "What it reads"

## Workflow follow-up

- The change is archived in the same pull request.
