# Tasks

## 1. FFmpeg libraries

- [x] 1.1 Write the tests of the pin file, the stamp and the refusal to remove a foreign
      directory in `xtask/src/ffmpeg.rs`
- [x] 1.2 Write `cargo xtask fetch-ffmpeg` and `crates/seizurecheck-decode/ffmpeg-pin.toml` with the
      digests of release `v9.0.2-1`
- [x] 1.3 Call the task from `ci/check.sh`, add `xz-utils` and `FFMPEG_DIR` to
      `ci/Containerfile`, and set `FFMPEG_DIR` and `MACOSX_DEPLOYMENT_TARGET` in
      `.cargo/config.toml`
- [x] 1.4 Add the Renovate manager for the pin file and check the config with Renovate's
      validator
- [x] 1.5 Check that each new `Cargo.lock` entry is at least seven days old, and hold `cc` back
      to 1.11.1

## 2. Fixtures

- [x] 2.1 Write the test pattern and the table of raw pixel formats in `tests/support/`
- [x] 2.2 Write `tests/fixtures/generate.sh` with a pinned FFmpeg in a container, and generate
      the fixtures, the damaged copies among them
- [x] 2.3 Write `tests/fixtures/README.md` with the licence note and the steps to regenerate

## 3. Decoder

- [x] 3.1 Write the unit tests and the code of `colour`, `timing` and `picture`
- [x] 3.2 Write `ffi` with the log callback, each unsafe block with a safety comment
- [x] 3.3 Write `video_file` with looping, and the public types
- [x] 3.4 Write the integration tests in `tests/decode/` for the scenarios of the `decoding`
      spec. They were written after the code compiled, from expected values fixed beforehand in
      the fixture table, so most were not seen to fail first
- [x] 3.5 Pin the SHA3-256 digest of every fixture's decoded frames in
      `tests/fixtures/digests.txt`
- [x] 3.6 Measure the decoding speed of a 1080p H.264 file with and without frame threads

## 4. Finish

- [x] 4.1 Write the records listed in `adr.md` and run `cargo xtask check-adr`
- [x] 4.2 Update `CONTEXT.md`, `README.md`, `docs/README.md` and the pages under `docs/agents/`
- [x] 4.3 Run `ci/run` until it prints "All checks passed."
- [x] 4.4 Start the workflow by hand and read the results of Linux, macOS and Windows

## 5. Review

- [x] 5.1 Fix what the review found: colour tags read as stored numbers, two stored times at
      one grid point, cover art that FFmpeg ranks above the video, packets without data, a
      fixture for every container of the list, and the fetch task's handling of its directory.
      Each fix came with its test in one step, so the tests were not seen to fail first. Two
      of the behaviours were seen to go wrong on the code before, with files made for the
      purpose: a packet without data ended the decoding, and the tag number 200 was refused
      under the name of another tag
- [x] 5.2 State the damage the decoder cannot notice in the spec and in
      `docs/adr/0080-an-error-in-ffmpegs-log-ends-the-decoding.md`, with a fixture and a test
      for a bare stream cut at a frame boundary
- [x] 5.3 Fix what the second review round found: an H.264 stream that starts with an IDR
      picture and skips a frame number is damage, a packet without data is left out only for
      Theora and is damage elsewhere, a stored time that does not rise is an error also at a
      taken grid point, colour tags are written in words in the error about a change, and
      the six lossless fixtures added in 5.1 are compared sample for sample. The code before
      this step was seen to decode a trial H.264 stream with one frame removed without an
      error, 19 frames of 20
- [x] 5.4 Fix what the third review round found: the decoder reads the frame numbers of an
      H.264 stream itself, in `crates/seizurecheck-decode/src/h264.rs`, because FFmpeg's debug
      message came for 12 of 24 trial files that lack a frame others depend on. Fixtures and
      tests for a frame missing between frames nothing depends on, for a stream that starts
      without an IDR picture, for a packet without data in raw video and for a stored time
      that repeats. The reader came with its unit tests in one step, and the fixture tests
      after it. Run afterwards on the code before this step, the tests for a frame missing
      between frames nothing depends on and for a stream without an IDR start fail, because
      the damaged file decodes to its end. The tests for the packet without data and the
      repeated time pass there: they are new fixtures for rules the code had
- [x] 5.5 Fix what the fourth review round found: the reader of H.264 frame numbers takes a
      new configuration that a packet brings along, and forgets a sequence parameter set it
      cannot read as FFmpeg reads it. Both fixture tests fail on the code before this step:
      `both_halves_of_a_stream_whose_parameter_sets_change_decode_to_the_source`, because
      `h264-new-parameter-sets.flv` is refused there, and
      `a_frame_missing_after_the_parameter_sets_changed_is_damage`, because the error names
      other frame numbers. The new unit tests came with their code in one step. The decision
      got a record of its own,
      `docs/adr/0085-a-frame-missing-from-an-h264-stream-is-found-by-its-frame-numbers.md`
- [x] 5.6 Answer the fifth review round, which left no finding that changes what the decoder
      does for a stream H.264 allows: the comments, the record and the requirement say what
      the reader does where they said something else, a unit test pins the shortest
      configuration record, and issue 27 holds the five rare cases in which the reader and
      FFmpeg differ

## Workflow follow-up

- Archive this change in the same pull request: `openspec archive add-video-decoding --yes`
- Run `ci/run` again after archiving
