## 1. Refuse a second PNG in a png_pipe file

- [x] 1.1 Write the failing test `a_png_file_that_holds_a_second_png_after_the_first_is_refused` reading `still-written-twice.png`, and watch it fail because two frames are yielded with no error.
- [x] 1.2 Add the `PngPipe` packet rule that refuses a later packet starting with a PNG or MNG signature after the first picture, naming its byte, and confirm single PNG and APNG decoding is unchanged.
- [x] 1.3 Pin `refused  still-written-twice.png` in `crates/seizurecheck-decode/tests/fixtures/digests.txt`, preserving every existing entry, and run `cargo test -p seizurecheck-decode --test decode`.
- [x] 1.4 Record ADR 0412, explain splitting concatenated PNGs at the named byte in `docs/reading-the-output.md`, and validate the change with `openspec validate refuse-a-second-png-after-the-first --strict`.

## Workflow follow-up

- Archive the change after implementation and strict validation pass, then run the full `ci/run` on the archived tree.
