# Tasks

## 1. Tests first

- [x] 1.1 The fixtures `vp9-alpha.webm`, `vp8-alpha.webm`, `vp9-alpha-not-stated.webm`,
      `vp9-alpha-after-opaque-frames.mkv`, `vp9-alpha-stated-without-alpha.webm` and
      `vp9-block-addition-2.webm` from `generate.sh`, with their lines in `digests.txt`
- [x] 1.2 The decoder tests of `tests/decode/coded_alpha.rs`. Before the fix the refusal test
      failed with "vp9-alpha.webm decodes to its end without an error", and the two controls
      passed
- [x] 1.3 A command test of the exit code and the message
- [x] 1.4 A unit test that the addition counts only for VP8 and VP9

## 2. Implementation

- [x] 2.1 `carries_a_coded_alpha_picture` and the refusal in `Source::hold_next`

## 3. Records

- [x] 3.1 ADR 0331, the note in ADR 0076, the list in `docs/README.md` and the fixtures README
- [x] 3.2 The follow-up issue that decodes the second picture

## Workflow follow-up

The change is archived in the same pull request.
