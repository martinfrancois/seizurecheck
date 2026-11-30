# Tasks

## 1. Fixtures and tests first

- [x] 1.1 `closed_group` in `generate.sh` makes the seven streams with a true and a false mark,
      and the earlier fixture with a false mark is renamed as damaged; verified by regenerating
      every fixture with the other files unchanged
- [x] 1.2 Decode tests: the true-mark streams yield every frame, the false-mark streams end with
      damage at the packet of their first B picture that predicts from before the group;
      verified failing before the change
- [x] 1.3 Command tests: the reports of the true-mark streams list no interpretation about the
      mark, and the whole line on standard error for a false-mark stream is pinned

## 2. Implementation

- [x] 2.1 The decoder opens MPEG video with the motion vector export and checks the B pictures
      the parser marks; verified by the tests of group 1
- [x] 2.2 The note `closed_gop_pictures` and the interpretation `closed-gop-flag-taken-at-its-word`
      are removed; verified by the unit tests of the interpretations
- [x] 2.3 The export flag is cleared after the check; verified by `examples/decode_speed.rs` on
      the MPEG clips of the reference footage
- [x] 2.4 The digests of the new fixtures are pinned. The earlier fixture with a false mark,
      renamed, is now `refused` in place of its digest, and every other digest is unchanged;
      verified by `every_fixture_decodes_to_its_pinned_digest`
- [x] 2.5 The check follows the parser's mark of each B picture in decoding order, so that an MP4
      edit list that starts after the first picture does not make a sound file damaged, and
      checks the B pictures the edit list leaves out; verified by three edit-list fixtures, the
      first failing before the change

## 3. Records and docs

- [x] 3.1 ADR 0299, the narrowing line in ADR 0186 and the docs index; verified by
      `cargo xtask check-adr`
- [x] 3.2 The limits page loses its row on the mark, and the research page on FFmpeg's MPEG
      samples and the fixtures README say what is checked now
